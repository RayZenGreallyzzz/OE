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
    NonFinite(Entity),Capacity,PairLimit,SweepLimit,Overflow,Allocation,Budget(BudgetExceeded),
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
    /// Apply an instantaneous impulse in world units (delta velocity = J / mass).
    /// Invalid or overflowing inputs leave the body unchanged.
    pub fn apply_impulse(&mut self,impulse:Vec3)->Result<(),PhysicsError>{
        if !finite(impulse){return Err(PhysicsError::InvalidBody);}
        let axis=|v:f32,j:f32|(f64::from(v)+f64::from(j)/f64::from(self.mass)) as f32;
        self.set_velocity(Vec3::new(axis(self.velocity.x,impulse.x),
            axis(self.velocity.y,impulse.y),axis(self.velocity.z,impulse.z)))
    }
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
/// Sweep-and-prune limits across all solver passes. Sweep checks include
/// the terminating interval comparison; pair checks count narrow-phase calls.
#[derive(Debug,Clone,Copy)]
pub struct SpatialConfig{
    pub iterations:u32,
    pub max_sweep_checks:usize,
    pub max_pair_checks:usize,
}
impl Default for SpatialConfig{
    fn default()->Self{Self{iterations:4,max_sweep_checks:65_536,max_pair_checks:32_768}}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct SpatialReport{
    pub collision:CollisionReport,
    pub sweep_checks:usize,
}
#[derive(Clone,Copy)]
struct Bounds{index:usize,min:[f64;3],max:[f64;3]}
fn bounds(index:usize,p:&Pending)->Bounds{
    let v=[p.translation.x,p.translation.y,p.translation.z].map(f64::from);
    let r=f64::from(p.body.radius);
    Bounds{index,min:v.map(|x|x-r),max:v.map(|x|x+r)}
}
fn sweep_axis(bounds:&[Bounds])->usize{
    if bounds.is_empty(){return 0;}
    let mut min=bounds[0].min;let mut max=bounds[0].max;
    for b in bounds{
        for i in 0..3{min[i]=min[i].min(b.min[i]);max[i]=max[i].max(b.max[i]);}
    }
    let mut axis=0;
    for i in 1..3{if max[i]-min[i]>max[axis]-min[axis]{axis=i;}}
    axis
}
/// Snapshot bounds at the start of each pass, then solve candidates in
/// sorted interval order. Contacts introduced by correction are discovered
/// on the next pass, not guaranteed in the final pass.
fn spatial_pass(pending:&mut [Pending],scratch:&mut Vec<Bounds>,c:SpatialConfig,
    threshold:f32,report:&mut SpatialReport)->Result<(),PhysicsError>{
    scratch.clear();
    scratch.extend(pending.iter().enumerate().map(|(i,p)|bounds(i,p)));
    let axis=sweep_axis(scratch);
    scratch.sort_unstable_by(|a,b|a.min[axis].total_cmp(&b.min[axis]).then(a.index.cmp(&b.index)));
    for i in 0..scratch.len(){
        let a=scratch[i];
        for &b in &scratch[i+1..]{
            if report.sweep_checks==c.max_sweep_checks{return Err(PhysicsError::SweepLimit);}
            report.sweep_checks+=1;
            if b.min[axis]>a.max[axis]{break;}
            if (0..3).any(|k|a.max[k]<b.min[k]||b.max[k]<a.min[k]){continue;}
            if report.collision.pair_checks==c.max_pair_checks{return Err(PhysicsError::PairLimit);}
            report.collision.pair_checks+=1;
            let (lo,hi)=if a.index<b.index{(a.index,b.index)}else{(b.index,a.index)};
            let (left,right)=pending.split_at_mut(hi);
            if pair_contact(&mut left[lo],&mut right[0],threshold)?{
                report.collision.sphere_contacts+=1;
            }
        }
    }
    Ok(())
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
    Ok(step_impl(world,dt,config,None,None,budget)?.collision.physics)
}
/// Integrate and solve sphere/plane and sphere/sphere contacts. Positive
/// masses only; pair restitution is the lesser of the two coefficients.
/// Deterministic slot order, discrete sequential position/velocity correction.
/// All pair checks are budgeted up front; errors never partially update ECS.
/// This is a small-scene reference solver, not a spatial broad phase.
pub fn step_collisions(world:&mut World,dt:Duration,config:PhysicsConfig,
    collisions:CollisionConfig,budget:&Budget)->Result<CollisionReport,PhysicsError>{
    Ok(step_impl(world,dt,config,Some(collisions),None,budget)?.collision)
}
/// Spatial solver for sparse scenes; bounds regenerated each iteration.
/// No candidate list allocation. Both scan and narrow-phase limits abort
/// transactionally. Worst-case dense overlap remains quadratic.
pub fn step_spatial(world:&mut World,dt:Duration,config:PhysicsConfig,
    spatial:SpatialConfig,budget:&Budget)->Result<SpatialReport,PhysicsError>{
    step_impl(world,dt,config,None,Some(spatial),budget)
}
fn step_impl(world:&mut World,dt:Duration,config:PhysicsConfig,collisions:Option<CollisionConfig>,
    spatial:Option<SpatialConfig>,budget:&Budget)->Result<SpatialReport,PhysicsError>{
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
    if spatial.is_some_and(|c|!(1..=8).contains(&c.iterations)){
        return Err(PhysicsError::InvalidConfig);
    }
    let record=std::mem::size_of::<Pending>()+
        if spatial.is_some(){std::mem::size_of::<Bounds>()}else{0};
    let bytes=count.checked_mul(record).ok_or(PhysicsError::Overflow)?;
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
    let mut report=SpatialReport{collision:CollisionReport{physics:PhysicsReport{bodies:count,floor_contacts:0},pair_checks,sphere_contacts:0},sweep_checks:0};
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
    report.collision.sphere_contacts=sphere_contacts;
    if let Some(c)=spatial{
        let mut scratch=Vec::new();
        scratch.try_reserve_exact(count).map_err(|_|PhysicsError::Allocation)?;
        for _ in 0..c.iterations{
            spatial_pass(&mut pending,&mut scratch,c,config.bounce_threshold,&mut report)?;
            for p in &mut pending{floor_contact(p,config)?;}
        }
    }
    let floor_contacts=pending.iter().filter(|p|p.floor_contact).count();
    for p in pending{
        world.get_mut::<Transform>(p.entity).expect("preflight transform").translation=p.translation;
        world.get_mut::<SphereBody>(p.entity).expect("preflight body").velocity=p.velocity;
    }
    report.collision.physics.floor_contacts=floor_contacts;
    Ok(report)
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
    fn pair_world(ma:f32,mb:f32,va:f32,vb:f32)->(World,Entity,Entity){
        let mut w=World::new(2);
        let a=spawn(&mut w,5.,Vec3::new(va,0.,0.),1.);
        let b=spawn(&mut w,5.,Vec3::new(vb,0.,0.),1.);
        w.get_mut::<Transform>(a).unwrap().translation.x=-0.5;
        w.get_mut::<Transform>(b).unwrap().translation.x=0.5;
        w.insert(a,SphereBody::with_mass(0.5,Vec3::new(va,0.,0.),1.,ma).unwrap()).unwrap();
        w.insert(b,SphereBody::with_mass(0.5,Vec3::new(vb,0.,0.),1.,mb).unwrap()).unwrap();
        (w,a,b)
    }
    fn no_gravity()->PhysicsConfig{PhysicsConfig{gravity:Vec3::ZERO,..PhysicsConfig::default()}}
    fn one_pass()->CollisionConfig{CollisionConfig{iterations:1,max_pair_checks:1}}
    #[test]
    fn equal_mass_elastic_collision(){
        let (mut w,a,b)=pair_world(1.,1.,1.,-1.);
        let budget=Budget::new(1024);
        let r=step_collisions(&mut w,Duration::from_millis(10),no_gravity(),one_pass(),&budget).unwrap();
        assert_eq!((r.pair_checks,r.sphere_contacts),(1,1));
        assert_eq!(w.get::<SphereBody>(a).unwrap().velocity().x,-1.);
        assert_eq!(w.get::<SphereBody>(b).unwrap().velocity().x,1.);
        let distance=w.get::<Transform>(b).unwrap().translation.x-w.get::<Transform>(a).unwrap().translation.x;
        assert!((distance-1.).abs()<1e-6);
        assert_eq!(budget.used(),0);
    }
    #[test]
    fn unequal_mass_conserves_momentum_and_energy(){
        let (mut w,a,b)=pair_world(1.,3.,2.,0.);
        let budget=Budget::new(1024);
        step_collisions(&mut w,Duration::from_millis(10),no_gravity(),one_pass(),&budget).unwrap();
        let u=w.get::<SphereBody>(a).unwrap().velocity().x;
        let v=w.get::<SphereBody>(b).unwrap().velocity().x;
        assert!((u+1.).abs()<1e-6);assert!((v-1.).abs()<1e-6);
        assert!((u+3.*v-2.).abs()<1e-6);
        assert!((u*u+3.*v*v-4.).abs()<1e-6);
    }
    #[test]
    fn separating_overlap_corrected_without_impulse(){
        let (mut w,a,b)=pair_world(1.,1.,-1.,1.);
        w.get_mut::<Transform>(a).unwrap().translation.x=-0.1;
        w.get_mut::<Transform>(b).unwrap().translation.x=0.1;
        step_collisions(&mut w,Duration::from_millis(10),no_gravity(),one_pass(),&Budget::new(1024)).unwrap();
        assert_eq!(w.get::<SphereBody>(a).unwrap().velocity().x,-1.);
        assert_eq!(w.get::<SphereBody>(b).unwrap().velocity().x,1.);
        assert_eq!(w.get::<Transform>(a).unwrap().translation.x,-0.5);
        assert_eq!(w.get::<Transform>(b).unwrap().translation.x,0.5);
    }
    #[test]
    fn coincident_centers_and_floor_constraint(){
        let (mut w,a,b)=pair_world(1.,1.,0.,0.);
        for e in [a,b]{w.get_mut::<Transform>(e).unwrap().translation=Vec3::new(0.,0.5,0.);}
        let r=step_collisions(&mut w,Duration::from_millis(10),no_gravity(),
            CollisionConfig{iterations:4,max_pair_checks:4},&Budget::new(1024)).unwrap();
        assert_eq!(r.pair_checks,4);assert_eq!(r.physics.floor_contacts,2);
        assert_eq!(w.get::<Transform>(a).unwrap().translation,Vec3::new(-0.5,0.5,0.));
        assert_eq!(w.get::<Transform>(b).unwrap().translation,Vec3::new(0.5,0.5,0.));
    }
    #[test]
    fn pair_limit_and_invalid_iterations_are_transactional(){
        let (mut w,a,_)=pair_world(1.,1.,1.,-1.);
        let before=*w.get::<Transform>(a).unwrap();
        let budget=Budget::new(1024);
        for (c,error) in [(CollisionConfig{iterations:4,max_pair_checks:3},PhysicsError::PairLimit),
            (CollisionConfig{iterations:0,max_pair_checks:100},PhysicsError::InvalidConfig),
            (CollisionConfig{iterations:9,max_pair_checks:100},PhysicsError::InvalidConfig)]{
            assert_eq!(step_collisions(&mut w,Duration::from_millis(10),no_gravity(),c,&budget),Err(error));
            assert_eq!(*w.get::<Transform>(a).unwrap(),before);
            assert_eq!(w.get::<SphereBody>(a).unwrap().velocity().x,1.);
            assert_eq!(budget.used(),0);
        }
        assert!(matches!(step_collisions(&mut w,Duration::from_millis(10),no_gravity(),one_pass(),&Budget::new(0)),
            Err(PhysicsError::Budget(_))));
        assert_eq!(*w.get::<Transform>(a).unwrap(),before);
    }
    #[test]
    fn legacy_step_does_not_enable_pairs(){
        let (mut w,a,b)=pair_world(1.,1.,1.,-1.);
        step(&mut w,Duration::from_millis(10),no_gravity(),&Budget::new(1024)).unwrap();
        assert_eq!(w.get::<SphereBody>(a).unwrap().velocity().x,1.);
        assert_eq!(w.get::<SphereBody>(b).unwrap().velocity().x,-1.);
        for m in [0.,-1.,f32::NAN,f32::INFINITY]{
            assert!(SphereBody::with_mass(1.,Vec3::ZERO,0.5,m).is_err());
        }
    }
    #[test]
    fn spatial_matches_isolated_analytic_pair(){
        let (mut w,a,b)=pair_world(1.,3.,2.,0.);
        let budget=Budget::new(4096);
        let r=step_spatial(&mut w,Duration::from_millis(10),no_gravity(),
            SpatialConfig{iterations:1,max_sweep_checks:1,max_pair_checks:1},&budget).unwrap();
        assert_eq!(r.sweep_checks,1);
        assert_eq!(r.collision.pair_checks,1);
        assert_eq!(r.collision.sphere_contacts,1);
        assert!((w.get::<SphereBody>(a).unwrap().velocity().x+1.).abs()<1e-6);
        assert!((w.get::<SphereBody>(b).unwrap().velocity().x-1.).abs()<1e-6);
        assert_eq!(budget.used(),0);
    }
    #[test]
    fn sparse_scene_uses_longest_axis(){
        let mut w=World::new(256);
        for i in 0..256{
            let e=spawn(&mut w,5.,Vec3::ZERO,0.);
            w.get_mut::<Transform>(e).unwrap().translation.z=i as f32*4.;
        }
        let budget=Budget::new(64*1024);
        let r=step_spatial(&mut w,Duration::from_millis(10),no_gravity(),
            SpatialConfig{iterations:4,max_sweep_checks:1020,max_pair_checks:0},&budget).unwrap();
        assert_eq!(r.sweep_checks,1020);
        assert_eq!(r.collision.pair_checks,0);
        assert_eq!(r.collision.sphere_contacts,0);
        assert_eq!(budget.used(),0);
    }
    #[test]
    fn spatial_limits_rollback_after_contact(){
        for c in [SpatialConfig{iterations:2,max_sweep_checks:1,max_pair_checks:2},
            SpatialConfig{iterations:2,max_sweep_checks:2,max_pair_checks:1}]{
            let (mut w,a,b)=pair_world(1.,1.,1.,-1.);
            let before=*w.get::<Transform>(a).unwrap();
            let budget=Budget::new(4096);
            let r=step_spatial(&mut w,Duration::from_millis(10),no_gravity(),c,&budget);
            assert_eq!(r,Err(if c.max_sweep_checks==1{PhysicsError::SweepLimit}else{PhysicsError::PairLimit}));
            assert_eq!(*w.get::<Transform>(a).unwrap(),before);
            assert_eq!(w.get::<SphereBody>(a).unwrap().velocity().x,1.);
            assert_eq!(w.get::<SphereBody>(b).unwrap().velocity().x,-1.);
            assert_eq!(budget.used(),0);
        }
    }
    #[test]
    fn spatial_bounds_match_exhaustive_snapshot(){
        // No mutation: compare sweep candidates against exhaustive AABB pairs.
        let mut w=World::new(24);
        let mut snapshot=Vec::new();
        for i in 0..24{
            let e=spawn(&mut w,5.,Vec3::ZERO,0.);
            let body=SphereBody::new(0.2+(i%4) as f32*0.25,Vec3::ZERO,0.).unwrap();
            snapshot.push(Pending{entity:e,translation:Vec3::new(
                (i%5) as f32*0.7,5.+(i%3) as f32*0.5,(i%7) as f32*0.4),
                velocity:Vec3::ZERO,body,floor_contact:false});
        }
        let mut boxes:Vec<_>=snapshot.iter().enumerate().map(|(i,p)|bounds(i,p)).collect();
        let overlaps=|a:Bounds,b:Bounds|(0..3).all(|k|a.max[k]>=b.min[k]&&b.max[k]>=a.min[k]);
        let mut expected=Vec::new();
        for i in 0..boxes.len(){for j in i+1..boxes.len(){
            if overlaps(boxes[i],boxes[j]){expected.push((i,j));}
        }}
        for axis in 0..3{
            boxes.sort_unstable_by(|a,b|a.min[axis].total_cmp(&b.min[axis]).then(a.index.cmp(&b.index)));
            let mut actual=Vec::new();
            for i in 0..boxes.len(){
                for &b in &boxes[i+1..]{
                    let a=boxes[i];
                    if b.min[axis]>a.max[axis]{break;}
                    if overlaps(a,b){actual.push((a.index.min(b.index),a.index.max(b.index)));}
                }
            }
            actual.sort_unstable();
            assert_eq!(actual,expected);
        }
        assert!(!expected.is_empty());
    }
    #[test]
    fn spatial_rejects_invalid_iterations_and_scratch_budget(){
        let (mut w,a,_)=pair_world(1.,1.,1.,-1.);
        let before=*w.get::<Transform>(a).unwrap();
        let dt=Duration::from_millis(10);
        assert_eq!(step_spatial(&mut w,dt,no_gravity(),SpatialConfig{iterations:9,..SpatialConfig::default()},&Budget::new(4096)),
            Err(PhysicsError::InvalidConfig));
        let budget=Budget::new(2*std::mem::size_of::<Pending>());
        assert!(matches!(step_spatial(&mut w,dt,no_gravity(),SpatialConfig::default(),&budget),Err(PhysicsError::Budget(_))));
        assert_eq!(*w.get::<Transform>(a).unwrap(),before);
        assert_eq!(budget.used(),0);
    }
    #[test]
    fn impulse_respects_mass_and_rejects_overflow(){
        let mut a=SphereBody::with_mass(0.5,Vec3::ZERO,0.5,1.).unwrap();
        let mut b=SphereBody::with_mass(0.5,Vec3::ZERO,0.5,2.).unwrap();
        for body in [&mut a,&mut b]{body.apply_impulse(Vec3::new(4.,2.,0.)).unwrap();}
        assert_eq!(a.velocity(),Vec3::new(4.,2.,0.));
        assert_eq!(b.velocity(),Vec3::new(2.,1.,0.));
        let mut tiny=SphereBody::with_mass(0.5,Vec3::ZERO,0.,f32::MIN_POSITIVE).unwrap();
        assert!(tiny.apply_impulse(Vec3::new(f32::MAX,0.,0.)).is_err());
        assert_eq!(tiny.velocity(),Vec3::ZERO);
        assert!(b.apply_impulse(Vec3::new(f32::NAN,0.,0.)).is_err());
        assert_eq!(b.velocity(),Vec3::new(2.,1.,0.));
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
