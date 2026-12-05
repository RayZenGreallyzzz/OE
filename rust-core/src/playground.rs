//! Small reproducible physics/render integration scene, no platform dependencies.
use crate::{assets::{Assets,AssetError,Material,Vertex,cube},budget::Budget,
    ecs::{World,Entity,WorldError},fixed_step::FixedStep,math::{Vec2,Vec3,Transform},
    physics::{self,SphereBody,PhysicsConfig,SpatialConfig,PhysicsError,ContactConfig,ArenaBounds},picking::Ray,
    render::{self,Draw,MeshId,MaterialId,Renderable}};
use std::time::Duration;

pub const BALLS:usize=12;
pub const DRAWS:usize=BALLS+1;
pub const BALL_MESH:MeshId=MeshId(20);
pub const FLOOR_MESH:MeshId=MeshId(21);
const STEP:Duration=Duration::from_millis(10);
const RESET_STEPS:u64=700;
/// Diagnostic arena inside the visible floor; walls are logical, not meshes.
pub const DEMO_ARENA:ArenaBounds=ArenaBounds{min_x:-3.,max_x:3.,min_z:-3.,max_z:3.};

#[derive(Debug)]
pub enum PlaygroundError{Asset(AssetError),World(WorldError),Physics(PhysicsError)}
impl From<AssetError> for PlaygroundError{fn from(e:AssetError)->Self{Self::Asset(e)}}
impl From<WorldError> for PlaygroundError{fn from(e:WorldError)->Self{Self::World(e)}}
impl From<PhysicsError> for PlaygroundError{fn from(e:PhysicsError)->Self{Self::Physics(e)}}

/// Fixed-resolution unit-radius UV sphere. Pole degenerates omitted.
pub fn sphere_mesh()->(Vec<Vertex>,Vec<u32>){
    const RINGS:usize=12;
    const SLICES:usize=20;
    let mut vertices=Vec::with_capacity((RINGS+1)*(SLICES+1));
    let mut indices=Vec::with_capacity(6*(RINGS-1)*SLICES);
    for y in 0..=RINGS{
        let v=y as f32/RINGS as f32;
        let (s,c)=(v*std::f32::consts::PI).sin_cos();
        for x in 0..=SLICES{
            let u=x as f32/SLICES as f32;
            let (a,b)=(u*std::f32::consts::TAU).sin_cos();
            let position=if y==0{Vec3::new(0.,1.,0.)}else if y==RINGS{Vec3::new(0.,-1.,0.)}
                else{Vec3::new(s*b,c,s*a)};
            vertices.push(Vertex{position,uv:Vec2::new(u,v),normal:position,tangent:[0.;4]});
        }
    }
    for y in 0..RINGS{for x in 0..SLICES{
        let a=(y*(SLICES+1)+x) as u32;
        let b=a+(SLICES+1) as u32;
        if y!=0{indices.extend_from_slice(&[a,a+1,b]);}
        if y!=RINGS-1{indices.extend_from_slice(&[a+1,b+1,b]);}
    }}
    (vertices,indices)
}
/// Register two meshes and four opaque materials into a fresh namespace.
pub fn add_assets(assets:&mut Assets)->Result<(),AssetError>{
    let (v,i)=sphere_mesh();assets.add_mesh(BALL_MESH,&v,&i)?;
    let (v,i)=cube();assets.add_mesh(FLOOR_MESH,&v,&i)?;
    for (i,color) in [[235,145,40,255],[35,150,235,255],[70,210,130,255],[105,115,135,255]].into_iter().enumerate(){
        assets.add_material(MaterialId(20+i as u64),Material{color,texture:None})?;
    }
    Ok(())
}
fn initial(i:usize)->(Transform,SphereBody){
    let radius=0.32+(i%3) as f32*0.055;
    let position=Vec3::new((i%4) as f32*0.9-1.35,
        1.2+(i/4) as f32*1.05,(i/4) as f32*0.15-0.15);
    let velocity=Vec3::new(if i%2==0{0.28}else{-0.28},0.,if i%3==0{0.12}else{-0.06});
    (Transform{translation:position,scale:Vec3::ONE*radius,..Transform::default()},
        SphereBody::with_mass(radius,velocity,0.62,1.+(i%3) as f32*0.5).expect("valid demo body"))
}
#[derive(Debug,Default,Clone,Copy)]
pub struct PlaygroundReport{
    pub steps:u32,pub dropped:Duration,pub floor_contacts:usize,pub sphere_contacts:usize,
    pub sweep_checks:usize,pub pair_checks:usize,pub restarted:bool,
    pub wall_bodies:usize,
}
/// Stable demo-body order, never serialized ECS handles. Host clock is excluded.
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct DemoSnapshot{
    pub positions:[Vec3;BALLS],
    pub velocities:[Vec3;BALLS],
    pub friction:f32,
    pub arena:bool,
}
impl DemoSnapshot{
    pub fn valid(&self)->bool{
        (0.0..=1.0).contains(&self.friction)&&
        self.positions.iter().chain(self.velocities.iter()).all(|v|
            [v.x,v.y,v.z].iter().all(|x|x.is_finite()&&x.abs()<=10_000.))
    }
}
pub struct Playground{
    world:World,
    balls:[Entity;BALLS],
    clock:FixedStep,
    steps:u64,
    contacts:ContactConfig,
}
impl Playground{
    pub fn new()->Result<Self,PlaygroundError>{
        let mut world=World::new(DRAWS);
        let floor=world.spawn()?;
        world.insert(floor,Transform{translation:Vec3::new(0.,-0.1,0.),
            scale:Vec3::new(12.,0.2,12.),..Transform::default()})?;
        world.insert(floor,Renderable{mesh:FLOOR_MESH,material:MaterialId(23),visible:true})?;
        let mut ids=Vec::with_capacity(BALLS);
        for i in 0..BALLS{
            let e=world.spawn()?;
            let (t,b)=initial(i);
            world.insert(e,t)?;world.insert(e,b)?;
            world.insert(e,Renderable{mesh:BALL_MESH,material:MaterialId(20+(i%3) as u64),visible:true})?;
            ids.push(e);
        }
        Ok(Self{world,balls:ids.try_into().expect("fixed body count"),
            clock:FixedStep::new(STEP,8).expect("valid clock"),steps:0,contacts:ContactConfig::default()})
    }
    pub fn world(&self)->&World{&self.world}
    pub fn snapshot(&self)->DemoSnapshot{
        DemoSnapshot{
            positions:self.balls.map(|e|self.world.get::<Transform>(e).expect("demo transform").translation),
            velocities:self.balls.map(|e|self.world.get::<SphereBody>(e).expect("demo body").velocity()),
            friction:self.contacts.friction,arena:self.contacts.arena.is_some(),
        }
    }
    /// Construct a fresh validated scene. The caller swaps only on success.
    pub fn from_snapshot(snapshot:DemoSnapshot)->Result<Self,PlaygroundError>{
        if !snapshot.valid(){return Err(PhysicsError::InvalidConfig.into());}
        let mut scene=Self::new()?;
        scene.set_contacts(snapshot.friction,snapshot.arena)?;
        for (i,&e) in scene.balls.iter().enumerate(){
            scene.world.get_mut::<Transform>(e).expect("demo transform").translation=snapshot.positions[i];
            scene.world.get_mut::<SphereBody>(e).expect("demo body").set_velocity(snapshot.velocities[i])?;
        }
        Ok(scene)
    }
    pub fn contacts(&self)->ContactConfig{self.contacts}
    /// Only the fixed demo arena is offered; changing settings is non-destructive.
    /// New constraints take effect on the next successful simulation step.
    pub fn set_contacts(&mut self,friction:f32,arena:bool)->Result<(),PhysicsError>{
        if !(0.0..=1.0).contains(&friction){return Err(PhysicsError::InvalidConfig);}
        self.contacts=ContactConfig{friction,arena:arena.then_some(DEMO_ARENA)};Ok(())
    }
    /// Find the nearest analytic sphere, excluding hits behind the floor.
    /// The visual mesh approximates the collider; no GPU readback is used.
    pub fn pick(&self,ray:Ray)->Option<Entity>{
        let o=ray.origin();let d=ray.direction();
        // Occlusion by the visible floor box (12x0.2x12), not the infinite
        // physics plane. Suppress picking entirely from below the ground.
        if o.y<0.{return None;}
        let mut closest=100_f32;
        if d.y<0.{
            let t=-o.y/d.y;
            let p=o+d*t;
            if p.x.abs()<=6.&&p.z.abs()<=6.{closest=closest.min(t);}
        }
        let mut hit=None;
        for (e,t,b) in self.world.query2::<Transform,SphereBody>(){
            if let Some(distance)=ray.sphere(t.translation,b.radius(),closest){
                if hit.is_none()||distance<closest{closest=distance;hit=Some(e);}
            }
        }
        hit
    }
    /// Tap kick: same bounded upward/forward impulse for all masses.
    /// Ignore a kick that would push speed beyond the demo limit.
    pub fn kick(&mut self,ray:Ray)->Result<Option<Entity>,PhysicsError>{
        let Some(e)=self.pick(ray)else{return Ok(None);};
        let d=ray.direction();
        Ok(self.try_kick(e,Vec3::new(d.x*1.5,4.0,d.z*1.5))?.then_some(e))
    }
    /// Fixed horizontal/upward demonstration impulse for a selected sphere.
    /// Stale entities and non-dynamic objects are ignored; speed is capped.
    pub fn kick_selected(&mut self,e:Entity)->Result<bool,PhysicsError>{
        self.try_kick(e,Vec3::new(3.,4.,1.5))
    }
    fn try_kick(&mut self,e:Entity,impulse:Vec3)->Result<bool,PhysicsError>{
        let Some(current)=self.world.get::<SphereBody>(e)else{return Ok(false);};
        let mut body=*current;
        body.apply_impulse(impulse)?;
        if body.velocity().length()>8.{return Ok(false);}
        *self.world.get_mut::<SphereBody>(e).expect("preflight body")=body;
        Ok(true)
    }
    pub fn reset_clock(&mut self){self.clock=FixedStep::new(STEP,8).expect("valid clock");}
    pub fn restart(&mut self){
        for (i,&e) in self.balls.iter().enumerate(){
            let (t,b)=initial(i);
            *self.world.get_mut::<Transform>(e).expect("demo transform")=t;
            *self.world.get_mut::<SphereBody>(e).expect("demo body")=b;
        }
        self.steps=0;
    }
    pub fn advance(&mut self,elapsed:Duration,budget:&Budget)->Result<PlaygroundReport,PlaygroundError>{
        let plan=self.clock.advance(elapsed);
        let mut r=PlaygroundReport{dropped:plan.dropped,..Default::default()};
        for _ in 0..plan.steps{
            if self.steps==RESET_STEPS{self.restart();r.restarted=true;}
            let result=physics::step_spatial_contacts(&mut self.world,STEP,
                PhysicsConfig{max_bodies:BALLS,..Default::default()},
                SpatialConfig{iterations:4,max_sweep_checks:264,max_pair_checks:264},self.contacts,budget)?;
            let p=result.spatial;
            r.wall_bodies+=result.wall_bodies;
            self.steps+=1;r.steps+=1;
            r.floor_contacts+=p.collision.physics.floor_contacts;
            r.sphere_contacts+=p.collision.sphere_contacts;
            r.sweep_checks+=p.sweep_checks;r.pair_checks+=p.collision.pair_checks;
        }
        Ok(r)
    }
    pub fn extract(&self,out:&mut Vec<Draw>){
        assert!(!render::extract(&self.world,DRAWS,out));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn sphere_mesh_is_bounded_and_valid(){
        let (v,i)=sphere_mesh();assert_eq!(v.len(),273);assert_eq!(i.len(),1320);
        assert!(i.iter().all(|&n|(n as usize)<v.len()));
        assert!(v.iter().all(|v|(v.position.length()-1.).abs()<1e-5));
        for tri in i.chunks_exact(3){
            let a=v[tri[0] as usize].position;
            let b=v[tri[1] as usize].position;
            let c=v[tri[2] as usize].position;
            assert!((b-a).cross(c-a).length()>1e-5);
        }
    }
    #[test]
    fn scene_steps_contacts_and_restarts(){
        let budget=Budget::new(128*1024);
        let mut scene=Playground::new().unwrap();
        let mut assets=Assets::new(budget.clone(),6);add_assets(&mut assets).unwrap();
        let mut draws=Vec::new();scene.extract(&mut draws);assert_eq!(draws.len(),DRAWS);
        let before=draws[1].model;
        let baseline=budget.used();
        let mut floor=0;let mut contacts=0;let mut restarted=false;
        for _ in 0..1000{
            let r=scene.advance(STEP,&budget).unwrap();
            floor+=r.floor_contacts;contacts+=r.sphere_contacts;restarted|=r.restarted;
            assert_eq!(budget.used(),baseline);
        }
        scene.extract(&mut draws);
        assert_ne!(draws[1].model,before);
        assert!(floor>0&&contacts>0&&restarted);
        for (_,t,b) in scene.world().query2::<Transform,SphereBody>(){
            assert!(t.translation.y>=b.radius());
        }
        scene.restart();scene.extract(&mut draws);assert_eq!(draws[1].model,before);
        drop(assets);assert_eq!(budget.used(),0);
    }
    #[test]
    fn pick_nearest_and_kick_changes_velocity_not_position(){
        let mut p=Playground::new().unwrap();
        let near=p.balls[0];let far=p.balls[1];
        for (e,t) in [(near,Vec3::new(0.,2.,0.)),(far,Vec3::new(0.,2.,-2.))]{
            p.world.get_mut::<Transform>(e).unwrap().translation=t;
        }
        let ray=Ray::new(Vec3::new(0.,2.,5.),Vec3::new(0.,0.,-1.)).unwrap();
        assert_eq!(p.pick(ray),Some(near));
        let before=*p.world.get::<Transform>(near).unwrap();
        let old=p.world.get::<SphereBody>(near).unwrap().velocity();
        assert_eq!(p.kick(ray).unwrap(),Some(near));
        assert_eq!(*p.world.get::<Transform>(near).unwrap(),before);
        assert_eq!(p.world.get::<SphereBody>(near).unwrap().velocity(),old+Vec3::new(0.,4.,-1.5));
        let miss=Ray::new(Vec3::new(0.,10.,5.),Vec3::new(0.,1.,0.)).unwrap();
        assert_eq!(p.kick(miss).unwrap(),None);
        assert_eq!(p.kick(ray).unwrap(),None); // second kick exceeds speed cap
    }
    #[test]
    fn opt_in_contacts_and_selected_kick(){
        let mut p=Playground::new().unwrap();
        assert_eq!(p.contacts(),ContactConfig::default());
        assert_eq!(p.set_contacts(f32::NAN,true),Err(PhysicsError::InvalidConfig));
        assert_eq!(p.contacts(),ContactConfig::default());
        p.set_contacts(0.35,true).unwrap();
        let e=p.balls[0];
        let before=*p.world.get::<Transform>(e).unwrap();
        assert!(p.kick_selected(e).unwrap());
        assert_eq!(*p.world.get::<Transform>(e).unwrap(),before);
        let floor=p.world.query::<Renderable>().find(|(_,r)|r.mesh==FLOOR_MESH).unwrap().0;
        assert!(!p.kick_selected(floor).unwrap());
        p.world.get_mut::<Transform>(e).unwrap().translation=Vec3::new(2.67,2.,0.);
        p.world.get_mut::<SphereBody>(e).unwrap().set_velocity(Vec3::new(5.,0.,0.)).unwrap();
        let budget=Budget::new(4096);
        let r=p.advance(STEP,&budget).unwrap();
        assert!(r.wall_bodies>0);
        for (_,t,b) in p.world.query2::<Transform,SphereBody>(){
            assert!(t.translation.x<=DEMO_ARENA.max_x-b.radius());
            assert!(t.translation.x>=DEMO_ARENA.min_x+b.radius());
            assert!(t.translation.z<=DEMO_ARENA.max_z-b.radius());
            assert!(t.translation.z>=DEMO_ARENA.min_z+b.radius());
        }
        assert_eq!(budget.used(),0);
        p.restart();assert_eq!(p.contacts().friction,0.35);
        assert_eq!(p.contacts().arena,Some(DEMO_ARENA));
    }
    #[test]
    fn snapshot_restores_demo_state_without_handles(){
        let mut scene=Playground::new().unwrap();scene.set_contacts(0.7,true).unwrap();
        scene.advance(Duration::from_millis(50),&Budget::new(4096)).unwrap();
        let saved=scene.snapshot();let restored=Playground::from_snapshot(saved).unwrap();
        assert_eq!(restored.snapshot(),saved);
        let mut bad=saved;bad.positions[0].x=f32::NAN;
        assert!(Playground::from_snapshot(bad).is_err());
        assert_eq!(scene.snapshot(),saved);
    }
    #[test]
    fn stalls_have_bounded_catchup(){
        let mut p=Playground::new().unwrap();
        let r=p.advance(Duration::from_secs(1),&Budget::new(4096)).unwrap();
        assert_eq!(r.steps,8);assert_eq!(r.dropped,Duration::from_millis(920));
        p.reset_clock();
        assert_eq!(p.advance(Duration::from_millis(1),&Budget::new(4096)).unwrap().steps,0);
    }
}
