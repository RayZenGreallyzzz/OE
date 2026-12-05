//! Headless physics diagnostic, independent of graphics and windowing.
use oe_core::{budget::Budget,ecs::World,fixed_step::FixedStep,
    math::{Transform,Vec3},physics::{self,PhysicsConfig,SphereBody}};
use std::time::Duration;

fn main(){
    let budget=Budget::new(64*1024);
    let mut world=World::new(32);
    let mut entities=Vec::new();
    for i in 0..32{
        let entity=world.spawn().unwrap();
        world.insert(entity,Transform{translation:Vec3::new(i as f32,2.+i as f32*0.1,0.),
            ..Transform::default()}).unwrap();
        world.insert(entity,SphereBody::new(0.5,Vec3::ZERO,0.35).unwrap()).unwrap();
        entities.push(entity);
    }
    let mut clock=FixedStep::new(Duration::from_millis(10),8).unwrap();
    let config=PhysicsConfig{max_bodies:32,..PhysicsConfig::default()};
    let mut steps=0usize;
    let mut contacts=0usize;
    for _ in 0..500{
        let plan=clock.advance(Duration::from_millis(16));
        assert!(plan.dropped.is_zero());
        for _ in 0..plan.steps{
            let report=physics::step(&mut world,clock.step(),config,&budget).unwrap();
            assert_eq!(report.bodies,32);
            contacts+=report.floor_contacts;
            steps+=1;
        }
    }
    for e in entities{
        assert_eq!(world.get::<Transform>(e).unwrap().translation.y,0.5);
        assert_eq!(world.get::<SphereBody>(e).unwrap().velocity(),Vec3::ZERO);
    }
    assert_eq!(steps,800);
    assert!(contacts>0);
    assert_eq!(budget.used(),0);
    println!("Physics smoke passed: 32 spheres, {steps} fixed steps, {contacts} floor contacts, scratch released.");
    // Independent bounded collision scene: eight head-on pairs, far apart
    // so each pair has an analytic elastic-collision result.
    let mut world=World::new(16);
    let mut pairs=Vec::new();
    for i in 0..8{
        let mut ids=Vec::new();
        for (x,v,m) in [(-0.5,2.,1.),(0.5,0.,3.)]{
            let e=world.spawn().unwrap();
            world.insert(e,Transform{translation:Vec3::new(x,5.,i as f32*4.),..Transform::default()}).unwrap();
            world.insert(e,SphereBody::with_mass(0.5,Vec3::new(v,0.,0.),1.,m).unwrap()).unwrap();
            ids.push(e);
        }
        pairs.push((ids[0],ids[1]));
    }
    let report=physics::step_collisions(&mut world,Duration::from_millis(10),
        PhysicsConfig{gravity:Vec3::ZERO,max_bodies:16,..PhysicsConfig::default()},
        physics::CollisionConfig{iterations:2,max_pair_checks:240},&budget).unwrap();
    assert_eq!(report.pair_checks,240);
    assert!(report.sphere_contacts>=8);
    for (a,b) in pairs{
        assert!((world.get::<SphereBody>(a).unwrap().velocity().x+1.).abs()<1e-6);
        assert!((world.get::<SphereBody>(b).unwrap().velocity().x-1.).abs()<1e-6);
    }
    assert_eq!(budget.used(),0);
    println!("Collision smoke passed: 16 spheres, 240 bounded pair checks, eight elastic pairs, scratch released.");
    // Sparse scene: 256 spheres separated along Z. The sweep selects Z
    // automatically and never invokes narrow phase on disjoint intervals.
    let mut world=World::new(256);
    for i in 0..256{
        let e=world.spawn().unwrap();
        world.insert(e,Transform{translation:Vec3::new(0.,5.,i as f32*4.),..Transform::default()}).unwrap();
        world.insert(e,SphereBody::new(0.5,Vec3::ZERO,0.).unwrap()).unwrap();
    }
    let report=physics::step_spatial(&mut world,Duration::from_millis(10),
        PhysicsConfig{gravity:Vec3::ZERO,max_bodies:256,..PhysicsConfig::default()},
        physics::SpatialConfig{iterations:4,max_sweep_checks:1020,max_pair_checks:0},&budget).unwrap();
    assert_eq!(report.sweep_checks,1020);
    assert_eq!(report.collision.pair_checks,0);
    assert_eq!(report.collision.sphere_contacts,0);
    assert_eq!(budget.used(),0);
    println!("Spatial smoke passed: 256 sparse spheres, {} sweep checks, {} narrow-phase calls, scratch released.",
        report.sweep_checks,report.collision.pair_checks);
}
