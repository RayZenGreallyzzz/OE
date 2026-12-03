//! Repeatable bounded arena regression (CPU, no UI or GPU).
use oe_core::{budget::Budget,ecs::World,math::{Transform,Vec3},
    physics::{self,SphereBody,PhysicsConfig,SpatialConfig,ArenaBounds,ContactConfig}};
use std::time::Duration;
fn main(){
    let mut world=World::new(16);
    let budget=Budget::new(64*1024);
    let arena=ArenaBounds{min_x:-3.,max_x:3.,min_z:-3.,max_z:3.};
    let contacts=ContactConfig{friction:0.35,arena:Some(arena)};
    let config=PhysicsConfig{max_bodies:16,..Default::default()};
    let spatial=SpatialConfig{iterations:4,max_sweep_checks:480,max_pair_checks:480};
    for i in 0..16{
        let e=world.spawn().unwrap();
        let x=(i%4) as f32*1.4-2.1;
        let z=(i/4) as f32*1.4-2.1;
        world.insert(e,Transform{translation:Vec3::new(x,0.8+(i%3) as f32*0.4,z),..Transform::default()}).unwrap();
        world.insert(e,SphereBody::with_mass(0.4,Vec3::new(if i%4==0{-8.}else{5.},0.,if i>=12{6.}else{-3.}),0.45,1.+(i%3) as f32).unwrap()).unwrap();
    }
    let mut floors=0usize;let mut walls=0usize;let mut pairs=0usize;
    for _ in 0..500{
        let r=physics::step_spatial_contacts(&mut world,Duration::from_millis(10),config,spatial,contacts,&budget).unwrap();
        floors+=r.spatial.collision.physics.floor_contacts;walls+=r.wall_bodies;pairs+=r.spatial.collision.sphere_contacts;
        for (_,t,b) in world.query2::<Transform,SphereBody>(){
            assert!(t.translation.x>=arena.min_x+b.radius()&&t.translation.x<=arena.max_x-b.radius());
            assert!(t.translation.z>=arena.min_z+b.radius()&&t.translation.z<=arena.max_z-b.radius());
            assert!(t.translation.y>=b.radius());assert!(b.velocity().length().is_finite());
        }
        assert_eq!(budget.used(),0);
    }
    assert!(floors>0&&walls>0&&pairs>0);
    println!("Contact arena smoke passed: 16 spheres, 500 steps, {floors} floor body visits, {walls} wall body visits, {pairs} sphere contact visits");
}
